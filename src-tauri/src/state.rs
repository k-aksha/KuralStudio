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

    fn cancel_lock(&self) -> MutexGuard<'_, Option<CancellationToken>> {
        self.download_cancel
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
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
