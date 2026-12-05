//! Keep the computer from idle-sleeping while a long download or install runs.
//! The display may still turn off; only system sleep is held off. Dropping the
//! guard releases it, and so does the app exiting or crashing.

pub struct KeepAwake {
    #[cfg(target_os = "macos")]
    child: Option<std::process::Child>,
    #[cfg(windows)]
    release: Option<std::sync::mpsc::Sender<()>>,
}

impl KeepAwake {
    pub fn start() -> Self {
        #[cfg(target_os = "macos")]
        {
            // `-w <pid>` ends caffeinate on its own if this app goes away.
            let child = std::process::Command::new("/usr/bin/caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
            Self { child }
        }
        #[cfg(windows)]
        {
            // The request belongs to the thread that made it, so one parked
            // thread holds it for as long as the guard lives.
            use windows_sys::Win32::System::Power::{
                SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
            };
            let (release, wait) = std::sync::mpsc::channel::<()>();
            let spawned = std::thread::Builder::new()
                .name("keep-awake".into())
                .spawn(move || {
                    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
                    let _ = wait.recv();
                    unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
                });
            Self {
                release: spawned.ok().map(|_| release),
            }
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            Self {}
        }
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        #[cfg(windows)]
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn guard_starts_and_releases() {
        let guard = super::KeepAwake::start();
        drop(guard);
    }
}
