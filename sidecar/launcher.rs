use std::path::PathBuf;
use std::process::Command;

fn main() {
    let script = match locate_worker() {
        Some(path) => path,
        None => {
            eprintln!("The Tamil voice worker script was not found beside KuralStudio.");
            std::process::exit(1);
        }
    };
    let error = exec_python(&script);
    eprintln!("python3 could not start the voice engine: {error}");
    std::process::exit(1);
}

fn locate_worker() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let parent = exe.parent()?;
    let mut candidates = vec![
        parent.join("tts_worker.py"),
        parent.join("../Resources/tts_worker.py"),
    ];
    let mut dir = parent.to_path_buf();
    for _ in 0..8 {
        candidates.push(dir.join("sidecar/tts_worker.py"));
        if !dir.pop() {
            break;
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn python_bin(script: &std::path::Path) -> PathBuf {
    let mut dirs = Vec::new();
    if let Some(parent) = script.parent() {
        let mut dir = parent.to_path_buf();
        for _ in 0..6 {
            dirs.push(dir.clone());
            if !dir.pop() {
                break;
            }
        }
    }
    for dir in dirs {
        for candidate in [
            dir.join(".venv/bin/python"),
            dir.join("sidecar/.venv/bin/python"),
        ] {
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("python3")
}

#[cfg(unix)]
fn exec_python(script: &std::path::Path) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    Command::new(python_bin(script)).arg(script).exec()
}

#[cfg(not(unix))]
fn exec_python(script: &std::path::Path) -> std::io::Error {
    match Command::new("python").arg(script).status() {
        Ok(status) => std::io::Error::other(format!("python exited with {status}")),
        Err(error) => error,
    }
}
