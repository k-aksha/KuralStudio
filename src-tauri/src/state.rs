use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio_util::sync::CancellationToken;

use crate::db::{ComputeDevice, Database};
use crate::engine::{JobControl, NullEngine, TtsEngine};

pub struct AppState {
    pub db: Arc<Database>,
    pub app_data: PathBuf,
    pub engine: Arc<dyn TtsEngine>,
    pub jobs: Arc<JobControl>,
    download_cancel: Mutex<Option<CancellationToken>>,
    pub download_active: AtomicBool,
    /// True while the running download is the dictation model.
    pub dictation_downloading: AtomicBool,
    reload_engine_on_next_job: AtomicBool,
    pub runtime_installing: AtomicBool,
    runtime_cancel: Mutex<Option<CancellationToken>>,
    /// Recent setup failures (no tokens, no paths outside app data) for
    /// Copy diagnostics.
    recent_errors: Mutex<std::collections::VecDeque<String>>,
}

impl AppState {
    pub fn new(db: Database) -> Self {
        Self::create(
            db,
            std::env::temp_dir(),
            Arc::new(NullEngine),
            Arc::new(JobControl::new()),
        )
    }

    pub fn create(
        db: Database,
        app_data: PathBuf,
        engine: Arc<dyn TtsEngine>,
        jobs: Arc<JobControl>,
    ) -> Self {
        Self {
            db: Arc::new(db),
            app_data,
            engine,
            jobs,
            download_cancel: Mutex::new(None),
            download_active: AtomicBool::new(false),
            dictation_downloading: AtomicBool::new(false),
            reload_engine_on_next_job: AtomicBool::new(false),
            runtime_installing: AtomicBool::new(false),
            runtime_cancel: Mutex::new(None),
            recent_errors: Mutex::new(std::collections::VecDeque::new()),
        }
    }

    pub fn model_dir(&self) -> PathBuf {
        self.app_data.join("models/indicf5")
    }

    pub fn voices_dir(&self) -> PathBuf {
        self.app_data.join("voices")
    }

    pub fn outputs_dir(&self) -> PathBuf {
        self.app_data.join("outputs")
    }

    pub fn temp_dir(&self) -> PathBuf {
        self.app_data.join("temp")
    }

    pub fn note_compute_device(&self, before: ComputeDevice, after: ComputeDevice) {
        if before != after {
            self.reload_engine_on_next_job.store(true, Ordering::SeqCst);
        }
    }

    pub fn take_engine_reload(&self) -> bool {
        self.reload_engine_on_next_job.swap(false, Ordering::SeqCst)
    }

    pub fn begin_download(&self) -> CancellationToken {
        let token = CancellationToken::new();
        *self.cancel_lock() = Some(token.clone());
        token
    }

    pub fn cancel_download(&self) {
        if let Some(token) = self.cancel_lock().as_ref() {
            token.cancel();
        }
    }

    pub fn finish_download(&self) {
        *self.cancel_lock() = None;
    }

    pub fn begin_runtime_install(&self) -> CancellationToken {
        let token = CancellationToken::new();
        *lock(&self.runtime_cancel) = Some(token.clone());
        token
    }

    pub fn cancel_runtime_install(&self) {
        if let Some(token) = lock(&self.runtime_cancel).as_ref() {
            token.cancel();
        }
    }

    pub fn finish_runtime_install(&self) {
        *lock(&self.runtime_cancel) = None;
    }

    pub fn note_error(&self, step: &str, message: &str) {
        let mut errors = lock(&self.recent_errors);
        errors.push_back(format!(
            "{} {step}: {message}",
            chrono::Utc::now().format("%Y-%m-%d %H:%M:%SZ")
        ));
        while errors.len() > 10 {
            errors.pop_front();
        }
    }

    pub fn recent_errors(&self) -> Vec<String> {
        lock(&self.recent_errors).iter().cloned().collect()
    }

    fn cancel_lock(&self) -> MutexGuard<'_, Option<CancellationToken>> {
        self.download_cancel
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::AppState;
    use crate::db::{temp_database, ComputeDevice};

    #[test]
    fn compute_device_change_marks_reload_for_the_next_job() {
        let (db, dir) = temp_database();
        let state = AppState::new(db);

        state.note_compute_device(ComputeDevice::Auto, ComputeDevice::Cpu);
        state.note_compute_device(ComputeDevice::Cpu, ComputeDevice::Cpu);
        assert!(state.take_engine_reload());
        assert!(!state.take_engine_reload());

        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cancel_token_stops_an_active_download() {
        let (db, dir) = temp_database();
        let state = AppState::new(db);
        let token = state.begin_download();
        assert!(!token.is_cancelled());
        state.cancel_download();
        assert!(token.is_cancelled());
        state.finish_download();
        state.cancel_download();
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }
}
