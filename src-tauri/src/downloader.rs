use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use crate::error::AppError;

pub const INDICF5_REPO: &str = "ai4bharat/IndicF5";
const VOCOS_REPO: &str = "charactr/vocos-mel-24khz";

/// Exact commits we tested against. Pinning means an upstream change can never
/// silently swap the weights under a user, and the hashes Hugging Face reports
/// for these commits are what every downloaded file is checked against.
pub const INDICF5_REVISION: &str = "fb652a96e508091045890dae5bb99fe511facbcf";
const VOCOS_REVISION: &str = "0feb3fdd929bcd6649e0e7c5a688cf7dd012ef21";

/// Attempts in a row that make no progress before a file is given up on.
const MAX_ATTEMPTS: u32 = 6;
/// A connection that sends nothing for this long is treated as dropped.
const STALL_TIMEOUT: Duration = Duration::from_secs(45);

/// Commit to download a repo at: pinned for the models we ship support for,
/// `main` for a custom repo the user typed in.
pub fn pinned_revision(repo: &str) -> &'static str {
    if repo.eq_ignore_ascii_case(INDICF5_REPO) {
        INDICF5_REVISION
    } else {
        "main"
    }
}

pub fn normalize_hf_repo(input: &str) -> Result<String, AppError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::io("Enter a Hugging Face model id, like ai4bharat/IndicF5."));
    }
    let mut repo = trimmed.trim_end_matches('/').to_string();
    if let Some(rest) = repo
        .strip_prefix("https://huggingface.co/")
        .or_else(|| repo.strip_prefix("http://huggingface.co/"))
    {
        repo = rest
            .split('/')
            .filter(|part| !part.is_empty())
            .take(2)
            .collect::<Vec<_>>()
            .join("/");
    }
    let parts: Vec<_> = repo.split('/').filter(|part| !part.is_empty()).collect();
    if parts.len() != 2
        || parts.iter().any(|part| {
            !part
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        })
    {
        return Err(AppError::io(
            "Use a Hugging Face model id like owner/model-name.",
        ));
    }
    Ok(format!("{}/{}", parts[0], parts[1]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelStatusState {
    Missing,
    Downloading,
    Ready,
    Corrupted,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub state: ModelStatusState,
    pub active_model_path: Option<String>,
    pub model_name: String,
    pub installed_size_bytes: u64,
    pub has_hf_token: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub file_name: String,
    pub file_index: u32,
    pub total_files: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub overall_percent: f64,
    pub speed_bytes_per_sec: f64,
    /// downloading | retrying | verifying
    pub phase: &'static str,
    /// Seconds until the next attempt while `phase` is retrying.
    pub retry_in_secs: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VerifiedFile {
    pub filename: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct RemoteFile {
    pub relative_path: String,
    pub size: u64,
    pub url: String,
    /// sha256 of the content (Hugging Face's LFS oid), when the server shared it.
    pub sha256: Option<String>,
    /// Git blob sha1 (small, non-LFS files), when the server shared it.
    pub git_sha1: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TreeEntry {
    #[serde(rename = "type")]
    kind: String,
    path: String,
    size: Option<u64>,
    oid: Option<String>,
    lfs: Option<LfsInfo>,
}

#[derive(Debug, Deserialize)]
struct LfsInfo {
    size: Option<u64>,
    oid: Option<String>,
}

pub fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .user_agent("kuralstudio/0.1")
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| AppError::io("Could not start the download."))
}

/// The vocoder IndicF5 needs, at its pinned commit.
pub async fn vocos_files(token: &str) -> Result<Vec<RemoteFile>, AppError> {
    let files = hf_repo_files_at(VOCOS_REPO, token, VOCOS_REVISION, |path| {
        path == "config.yaml" || path == "pytorch_model.bin"
    })
    .await?;
    if files.len() != 2 {
        return Err(AppError::DownloadFailed(
            "Hugging Face did not list the vocoder files.".into(),
        ));
    }
    Ok(files)
}

pub async fn hf_repo_files(repo: &str, token: &str) -> Result<Vec<RemoteFile>, AppError> {
    let repo = normalize_hf_repo(repo)?;
    hf_repo_files_at(&repo, token, pinned_revision(&repo), should_download).await
}

/// List a repo's files at `revision`, keeping those `keep` accepts.
pub async fn hf_repo_files_at(
    repo: &str,
    token: &str,
    revision: &str,
    keep: fn(&str) -> bool,
) -> Result<Vec<RemoteFile>, AppError> {
    let repo = normalize_hf_repo(repo)?;
    let tree_url = format!("https://huggingface.co/api/models/{repo}/tree/{revision}");
    let resolve_base = format!("https://huggingface.co/{repo}/resolve/{revision}");
    let client = http_client()?;
    Ok(collect_files(&client, &tree_url, &resolve_base, token)
        .await?
        .into_iter()
        .filter(|file| keep(&file.relative_path))
        .collect())
}

pub fn needs_vocos_companion(repo: &str) -> bool {
    let lower = repo.to_ascii_lowercase();
    lower.contains("indicf5") || lower.contains("inf5") || lower.contains("f5-tts") || lower.contains("f5_tts")
}

pub async fn collect_files(
    client: &reqwest::Client,
    tree_url: &str,
    resolve_base: &str,
    token: &str,
) -> Result<Vec<RemoteFile>, AppError> {
    walk_tree(client, tree_url, tree_url, resolve_base, token).await
}

async fn walk_tree(
    client: &reqwest::Client,
    root_url: &str,
    page_url: &str,
    resolve_base: &str,
    token: &str,
) -> Result<Vec<RemoteFile>, AppError> {
    let entries = list_tree(client, page_url, token).await?;
    let root = root_url
        .split('?')
        .next()
        .unwrap_or(root_url)
        .trim_end_matches('/');
    let mut files = Vec::new();
    for entry in entries {
        if entry.kind == "directory" {
            if is_sample_folder(&entry.path) {
                continue;
            }
            // Tree entries use repo-root paths (`f5_tts/configs`), so join them to the
            // root URL. Appending them to the current page repeats the parent and 404s.
            let child = format!("{root}/{}", encode_path(&entry.path));
            let nested = Box::pin(walk_tree(client, root_url, &child, resolve_base, token)).await?;
            files.extend(nested);
            continue;
        }
        if entry.kind != "file" || !is_wanted_file(&entry.path) {
            continue;
        }
        let size = entry
            .lfs
            .as_ref()
            .and_then(|lfs| lfs.size)
            .or(entry.size)
            .unwrap_or(0);
        // Gated repos hide the LFS oid from anonymous callers (it comes back
        // masked), so only trust values that look like real hashes.
        let (sha256, git_sha1) = match &entry.lfs {
            Some(lfs) => (lfs.oid.clone().filter(|oid| is_hex(oid, 64)), None),
            None => (None, entry.oid.clone().filter(|oid| is_hex(oid, 40))),
        };
        let url = format!("{resolve_base}/{}", encode_path(&entry.path));
        files.push(RemoteFile {
            relative_path: entry.path,
            size,
            url,
            sha256: sha256.map(|oid| oid.to_ascii_lowercase()),
            git_sha1: git_sha1.map(|oid| oid.to_ascii_lowercase()),
        });
    }
    Ok(files)
}

async fn list_tree(
    client: &reqwest::Client,
    url: &str,
    token: &str,
) -> Result<Vec<TreeEntry>, AppError> {
    let mut request = client.get(url);
    if !token.trim().is_empty() {
        request = request.header("Authorization", format!("Bearer {}", token.trim()));
    }
    let response = request
        .send()
        .await
        .map_err(|_| AppError::DownloadFailed("Could not reach Hugging Face.".into()))?;
    match response.status().as_u16() {
        401 | 403 => return Err(AppError::hf_auth_failed()),
        status if !response.status().is_success() => {
            return Err(AppError::DownloadFailed(format!(
                "Hugging Face returned status {status} while listing the model."
            )));
        }
        _ => {}
    }
    response
        .json::<Vec<TreeEntry>>()
        .await
        .map_err(|_| AppError::DownloadFailed("Hugging Face sent an unexpected file list.".into()))
}

/// Download `files` into `dest_dir`, resuming any `.part` left by an earlier
/// try, retrying dropped connections, and checking every file against the
/// hash Hugging Face published for it. Files already present and intact are
/// kept, so a repair only re-fetches what is missing or damaged.
pub async fn download_files(
    client: &reqwest::Client,
    files: &[RemoteFile],
    dest_dir: &Path,
    token: &str,
    cancel: &CancellationToken,
    mut on_progress: impl FnMut(DownloadProgressEvent),
) -> Result<(), AppError> {
    tokio::fs::create_dir_all(dest_dir)
        .await
        .map_err(|_| AppError::io("Could not create the model folder."))?;
    let total_bytes = files.iter().map(|file| file.size).sum::<u64>().max(1);
    let total_files = files.len() as u32;
    let mut verified = Vec::new();
    let mut completed_bytes = 0u64;

    for (index, file) in files.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(AppError::DownloadCancelled);
        }
        let mut progress = Progress {
            file,
            file_index: index as u32 + 1,
            total_files,
            completed_bytes,
            total_bytes,
            on_progress: &mut on_progress,
        };
        let dest = safe_join(dest_dir, &file.relative_path);
        let part = part_path(&dest);
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|_| AppError::io("Could not create the model folder."))?;
        }

        // Keep a file from an earlier run when it is still intact.
        let mut digest = None;
        if let Ok(meta) = tokio::fs::metadata(&dest).await {
            if meta.is_file() && (file.size == 0 || meta.len() == file.size) {
                progress.emit(meta.len(), 0.0, "verifying", 0);
                match check_file(&dest, file).await {
                    Ok(sha) => digest = Some(sha),
                    Err(_) => {
                        let _ = tokio::fs::remove_file(&dest).await;
                    }
                }
            }
        }
        let digest = match digest {
            Some(digest) => digest,
            None => {
                let digest = download_with_retry(client, file, &part, token, cancel, &mut progress).await?;
                tokio::fs::rename(&part, &dest).await.map_err(|_| {
                    AppError::DownloadFailed(format!("Could not save {}.", file.relative_path))
                })?;
                digest
            }
        };
        let size = tokio::fs::metadata(&dest)
            .await
            .map(|meta| meta.len())
            .unwrap_or(file.size);
        completed_bytes += file.size.max(size);
        verified.push(VerifiedFile {
            filename: file.relative_path.clone(),
            size_bytes: size,
            sha256: digest,
        });
    }

    write_verified(dest_dir, &verified).await?;
    on_progress(DownloadProgressEvent {
        file_name: files.last().map(|file| file.relative_path.clone()).unwrap_or_default(),
        file_index: total_files,
        total_files,
        downloaded_bytes: total_bytes,
        total_bytes,
        overall_percent: 100.0,
        speed_bytes_per_sec: 0.0,
        phase: "downloading",
        retry_in_secs: 0,
    });
    Ok(())
}

struct Progress<'a, F: FnMut(DownloadProgressEvent)> {
    file: &'a RemoteFile,
    file_index: u32,
    total_files: u32,
    completed_bytes: u64,
    total_bytes: u64,
    on_progress: &'a mut F,
}

impl<F: FnMut(DownloadProgressEvent)> Progress<'_, F> {
    fn emit(&mut self, file_bytes: u64, speed: f64, phase: &'static str, retry_in_secs: u32) {
        let seen = (self.completed_bytes + file_bytes).min(self.total_bytes);
        (self.on_progress)(DownloadProgressEvent {
            file_name: self.file.relative_path.clone(),
            file_index: self.file_index,
            total_files: self.total_files,
            downloaded_bytes: seen,
            total_bytes: self.total_bytes,
            overall_percent: (seen as f64 / self.total_bytes as f64) * 100.0,
            speed_bytes_per_sec: speed,
            phase,
            retry_in_secs,
        });
    }
}

/// Why one attempt stopped: worth trying again, or not.
enum Stop {
    Retry(AppError),
    Fatal(AppError),
}

async fn download_with_retry<F: FnMut(DownloadProgressEvent)>(
    client: &reqwest::Client,
    file: &RemoteFile,
    part: &Path,
    token: &str,
    cancel: &CancellationToken,
    progress: &mut Progress<'_, F>,
) -> Result<String, AppError> {
    let mut failures = 0u32;
    loop {
        let before = part_len(part).await;
        let outcome = match download_attempt(client, file, part, token, cancel, progress).await {
            Ok(()) => {
                progress.emit(file.size, 0.0, "verifying", 0);
                match check_file(part, file).await {
                    Ok(digest) => return Ok(digest),
                    Err(error) => {
                        // A corrupt part cannot be resumed; start that file over.
                        let _ = tokio::fs::remove_file(part).await;
                        Stop::Retry(error)
                    }
                }
            }
            Err(stop) => stop,
        };
        let error = match outcome {
            Stop::Fatal(error) => return Err(error),
            Stop::Retry(error) => error,
        };
        // Any progress resets the count, so a slow, flaky line still finishes.
        if part_len(part).await > before {
            failures = 0;
        }
        failures += 1;
        if failures >= MAX_ATTEMPTS {
            return Err(error);
        }
        let wait = backoff_secs(failures);
        progress.emit(part_len(part).await, 0.0, "retrying", wait);
        tokio::select! {
            _ = cancel.cancelled() => return Err(AppError::DownloadCancelled),
            _ = tokio::time::sleep(Duration::from_secs(wait as u64)) => {}
        }
    }
}

fn backoff_secs(failures: u32) -> u32 {
    if cfg!(test) {
        return 0;
    }
    (1u32 << failures.min(5)).min(30)
}

async fn part_len(part: &Path) -> u64 {
    tokio::fs::metadata(part).await.map(|meta| meta.len()).unwrap_or(0)
}

async fn download_attempt<F: FnMut(DownloadProgressEvent)>(
    client: &reqwest::Client,
    file: &RemoteFile,
    part: &Path,
    token: &str,
    cancel: &CancellationToken,
    progress: &mut Progress<'_, F>,
) -> Result<(), Stop> {
    let name = &file.relative_path;
    let mut have = part_len(part).await;
    if file.size > 0 && have > file.size {
        let _ = tokio::fs::remove_file(part).await;
        have = 0;
    }
    if file.size > 0 && have == file.size {
        return Ok(()); // finished last time; only the check is left
    }

    let mut request = client.get(&file.url);
    if !token.trim().is_empty() {
        request = request.header("Authorization", format!("Bearer {}", token.trim()));
    }
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(Stop::Fatal(AppError::DownloadCancelled)),
        response = request.send() => response.map_err(|_| {
            Stop::Retry(AppError::DownloadFailed(format!(
                "Could not reach Hugging Face to download {name}. Check your internet connection."
            )))
        })?,
    };
    let status = response.status().as_u16();
    let resumed = match status {
        206 => true,
        200 => false,
        401 => return Err(Stop::Fatal(AppError::hf_token_invalid())),
        403 => return Err(Stop::Fatal(AppError::hf_auth_failed())),
        404 => {
            return Err(Stop::Fatal(AppError::DownloadFailed(format!(
                "Hugging Face no longer has {name} at the expected version."
            ))))
        }
        416 => {
            let _ = tokio::fs::remove_file(part).await;
            return Err(Stop::Retry(AppError::DownloadFailed(format!(
                "{name} has to start over."
            ))));
        }
        429 | 500..=599 => {
            return Err(Stop::Retry(AppError::DownloadFailed(format!(
                "Hugging Face is busy (status {status}). Try again in a few minutes."
            ))))
        }
        _ => {
            return Err(Stop::Fatal(AppError::DownloadFailed(format!(
                "Could not download {name} (status {status})."
            ))))
        }
    };
    let mut writer = if resumed {
        tokio::fs::OpenOptions::new().append(true).open(part).await
    } else {
        have = 0;
        tokio::fs::File::create(part).await
    }
    .map_err(|_| Stop::Fatal(write_error(name)))?;

    let mut stream = response.bytes_stream();
    let mut downloaded = have;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut window_start = Instant::now();
    let mut window_bytes = 0u64;
    loop {
        let chunk = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = writer.flush().await;
                return Err(Stop::Fatal(AppError::DownloadCancelled));
            }
            chunk = tokio::time::timeout(STALL_TIMEOUT, stream.next()) => chunk,
        };
        let bytes = match chunk {
            Ok(Some(Ok(bytes))) => bytes,
            Ok(None) => break,
            Ok(Some(Err(_))) | Err(_) => {
                let _ = writer.flush().await;
                return Err(Stop::Retry(AppError::DownloadFailed(format!(
                    "The connection dropped while downloading {name}."
                ))));
            }
        };
        writer
            .write_all(&bytes)
            .await
            .map_err(|_| Stop::Fatal(write_error(name)))?;
        downloaded += bytes.len() as u64;
        window_bytes += bytes.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(100) {
            let speed = window_bytes as f64 / window_start.elapsed().as_secs_f64().max(0.001);
            progress.emit(downloaded, speed, "downloading", 0);
            last_emit = Instant::now();
            window_start = Instant::now();
            window_bytes = 0;
        }
    }
    writer.flush().await.map_err(|_| Stop::Fatal(write_error(name)))?;
    drop(writer);
    if file.size > 0 && downloaded != file.size {
        return Err(Stop::Retry(AppError::DownloadFailed(format!(
            "{name} arrived incomplete."
        ))));
    }
    Ok(())
}

fn write_error(name: &str) -> AppError {
    AppError::DownloadFailed(format!(
        "Could not save {name}. Check that the disk has free space."
    ))
}

/// Hash a finished file and compare it with what Hugging Face published.
/// Returns the sha256 (recorded in `.verified`).
async fn check_file(path: &Path, file: &RemoteFile) -> Result<String, AppError> {
    let path = path.to_path_buf();
    let expected_size = file.size;
    let want_sha256 = file.sha256.clone();
    let want_sha1 = file.git_sha1.clone();
    let name = file.relative_path.clone();
    tokio::task::spawn_blocking(move || {
        let (size, sha256, git_sha1) = hash_file(&path, want_sha1.is_some())
            .map_err(|_| AppError::DownloadFailed(format!("Could not read {name} to check it.")))?;
        let mismatch = (expected_size > 0 && size != expected_size)
            || want_sha256.as_deref().is_some_and(|want| want != sha256)
            || want_sha1
                .as_deref()
                .is_some_and(|want| Some(want) != git_sha1.as_deref());
        if mismatch {
            return Err(AppError::DownloadFailed(format!(
                "{name} did not match the published checksum."
            )));
        }
        Ok(sha256)
    })
    .await
    .map_err(|_| AppError::DownloadFailed("Could not check the download.".into()))?
}

/// (size, sha256, git blob sha1 if asked) of a file, read once.
fn hash_file(path: &Path, git_sha1: bool) -> std::io::Result<(u64, String, Option<String>)> {
    use std::io::Read;
    let mut reader = std::fs::File::open(path)?;
    let size = reader.metadata()?.len();
    let mut sha256 = Sha256::new();
    let mut sha1 = git_sha1.then(|| {
        let mut hasher = sha1::Sha1::new();
        hasher.update(format!("blob {size}\0").as_bytes());
        hasher
    });
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        sha256.update(&buffer[..read]);
        if let Some(hasher) = sha1.as_mut() {
            hasher.update(&buffer[..read]);
        }
    }
    Ok((
        size,
        hex::encode(sha256.finalize()),
        sha1.map(|hasher| hex::encode(hasher.finalize())),
    ))
}

pub async fn write_verified(dir: &Path, files: &[VerifiedFile]) -> Result<(), AppError> {
    let body = serde_json::to_vec_pretty(files)
        .map_err(|_| AppError::io("Could not write the model verification file."))?;
    let temp = dir.join(".verified.tmp");
    tokio::fs::write(&temp, body)
        .await
        .map_err(|_| AppError::io("Could not write the model verification file."))?;
    tokio::fs::rename(temp, dir.join(".verified"))
        .await
        .map_err(|_| AppError::io("Could not write the model verification file."))?;
    Ok(())
}

pub fn inspect_directory(dir: &Path) -> (ModelStatusState, u64) {
    if !dir.is_dir() {
        return (ModelStatusState::Missing, 0);
    }
    if let Some(files) = read_verified(dir) {
        if files.is_empty() {
            return (ModelStatusState::Corrupted, 0);
        }
        let mut size = 0u64;
        for file in &files {
            let path = safe_join(dir, &file.filename);
            match std::fs::metadata(&path) {
                Ok(meta) if meta.is_file() && meta.len() == file.size_bytes => size += meta.len(),
                _ => return (ModelStatusState::Corrupted, size),
            }
        }
        return (ModelStatusState::Ready, size);
    }
    if has_weights(dir) {
        return (ModelStatusState::Ready, directory_size(dir));
    }
    (ModelStatusState::Missing, 0)
}

pub fn has_weights(dir: &Path) -> bool {
    let config = dir.join("config.json").is_file();
    config && weight_file(dir).is_some()
}

fn weight_file(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "safetensors" | "pt" | "bin") {
            return Some(path);
        }
    }
    None
}

fn read_verified(dir: &Path) -> Option<Vec<VerifiedFile>> {
    let body = std::fs::read_to_string(dir.join(".verified")).ok()?;
    serde_json::from_str(&body).ok()
}

fn directory_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len())
        .sum()
}

fn safe_join(root: &Path, relative: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in relative.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            continue;
        }
        path.push(part);
    }
    path
}

fn is_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Never fetch repo housekeeping or demo audio.
fn is_wanted_file(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    !is_sample_folder(path) && name != ".gitattributes" && !name.eq_ignore_ascii_case("readme.md")
}

pub fn should_download(path: &str) -> bool {
    if is_sample_folder(path) {
        return false;
    }
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    if name == ".gitattributes" || name.eq_ignore_ascii_case("readme.md") {
        return false;
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "safetensors" | "bin" | "json" | "txt" | "py")
}

fn is_sample_folder(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| {
        matches!(
            part.to_ascii_lowercase().as_str(),
            "samples" | "sample" | "audio" | "audios"
        )
    })
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            let mut encoded = String::new();
            for byte in segment.bytes() {
                if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
                    encoded.push(byte as char);
                } else {
                    encoded.push_str(&format!("%{byte:02X}"));
                }
            }
            encoded
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(".part");
    dest.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn serve(bodies: Vec<(&'static str, Vec<u8>, bool)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let remaining = Arc::new(Mutex::new(bodies));
        std::thread::spawn(move || {
            for _ in 0..32 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buffer = [0u8; 2048];
                let _ = stream.read(&mut buffer);
                let request = String::from_utf8_lossy(&buffer);
                let path = request
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/");
                let bodies = Arc::clone(&remaining);
                let bodies = bodies.lock().unwrap();
                let found = bodies.iter().position(|(name, _, _)| *name == path);
                let range = request
                    .lines()
                    .find_map(|line| line.strip_prefix("range: bytes=").or(line.strip_prefix("Range: bytes=")))
                    .and_then(|rest| rest.trim().trim_end_matches('-').parse::<usize>().ok());
                if let Some(index) = found {
                    let (_, bytes, drip) = bodies[index].clone();
                    let (status, bytes) = match range {
                        Some(start) if start < bytes.len() => ("206 Partial Content", bytes[start..].to_vec()),
                        _ => ("200 OK", bytes),
                    };
                    let header = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    if drip {
                        for byte in bytes {
                            let _ = stream.write_all(&[byte]);
                            let _ = stream.flush();
                            std::thread::sleep(Duration::from_millis(40));
                        }
                    } else {
                        let _ = stream.write_all(&bytes);
                    }
                } else {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn download_writes_verified_files_and_progress() {
        let config = br#"{"ok":true}"#.to_vec();
        let weights = b"weights".to_vec();
        let tree = serde_json::json!([
            {"type":"file","path":"config.json","size": config.len()},
            {"type":"file","path":"README.md","size": 4},
            {"type":"directory","path":"samples"},
            {"type":"file","path":"model.safetensors","size": weights.len()}
        ]);
        let base = serve(vec![
            ("/tree", tree.to_string().into_bytes(), false),
            ("/files/config.json", config.clone(), false),
            ("/files/model.safetensors", weights.clone(), false),
        ]);
        let client = http_client().unwrap();
        let files = collect_files(&client, &format!("{base}/tree"), &format!("{base}/files"), "")
            .await
            .unwrap();
        assert_eq!(files.len(), 2);
        let dir = std::env::temp_dir().join(format!("kuralstudio-dl-{}", uuid::Uuid::new_v4()));
        let progress = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&progress);
        download_files(
            &client,
            &files,
            &dir,
            "",
            &CancellationToken::new(),
            move |event| sink.lock().unwrap().push(event.overall_percent),
        )
        .await
        .unwrap();
        assert!(dir.join("config.json").is_file());
        assert!(dir.join("model.safetensors").is_file());
        assert!(!dir.join("README.md").exists());
        assert!(dir.join(".verified").is_file());
        assert!(!progress.lock().unwrap().is_empty());
        let (state, size) = inspect_directory(&dir);
        assert_eq!(state, ModelStatusState::Ready);
        assert_eq!(size, (config.len() + weights.len()) as u64);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn cancel_keeps_the_partial_for_resume() {
        let payload = vec![1u8; 64];
        let tree = serde_json::json!([
            {"type":"file","path":"model.bin","size": payload.len()}
        ]);
        let base = serve(vec![
            ("/tree", tree.to_string().into_bytes(), false),
            ("/files/model.bin", payload, true),
        ]);
        let client = http_client().unwrap();
        let files = collect_files(&client, &format!("{base}/tree"), &format!("{base}/files"), "")
            .await
            .unwrap();
        let dir = std::env::temp_dir().join(format!("kuralstudio-cancel-{}", uuid::Uuid::new_v4()));
        let cancel = CancellationToken::new();
        let cancel_task = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            cancel_task.cancel();
        });
        let error = download_files(&client, &files, &dir, "", &cancel, |_| {})
            .await
            .unwrap_err();
        assert_eq!(error.code(), "DOWNLOAD_CANCELLED");
        let kept = std::fs::metadata(dir.join("model.bin.part")).unwrap().len();
        assert!(kept > 0 && kept < 64);
        assert!(!dir.join("model.bin").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn file_at(base: &str, name: &str, body: &[u8], sha256: Option<String>) -> RemoteFile {
        RemoteFile {
            relative_path: name.into(),
            size: body.len() as u64,
            url: format!("{base}/files/{name}"),
            sha256,
            git_sha1: None,
        }
    }

    #[tokio::test]
    async fn resumes_a_partial_with_a_range_request() {
        let body: Vec<u8> = (0..200u8).collect();
        let base = serve(vec![("/files/model.bin", body.clone(), false)]);
        let dir = std::env::temp_dir().join(format!("kuralstudio-resume-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // First 120 bytes from an earlier, interrupted run.
        std::fs::write(dir.join("model.bin.part"), &body[..120]).unwrap();
        let sha = hex::encode(Sha256::digest(&body));
        let file = file_at(&base, "model.bin", &body, Some(sha.clone()));
        download_files(&http_client().unwrap(), &[file], &dir, "", &CancellationToken::new(), |_| {})
            .await
            .unwrap();
        assert_eq!(std::fs::read(dir.join("model.bin")).unwrap(), body);
        assert!(!dir.join("model.bin.part").exists());
        assert_eq!(read_verified(&dir).unwrap()[0].sha256, sha);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn checksum_mismatch_fails_and_keeps_nothing() {
        let body = b"tampered weights".to_vec();
        let base = serve(vec![("/files/model.bin", body.clone(), false)]);
        let dir = std::env::temp_dir().join(format!("kuralstudio-badsum-{}", uuid::Uuid::new_v4()));
        let file = file_at(&base, "model.bin", &body, Some("0".repeat(64)));
        let error = download_files(&http_client().unwrap(), &[file], &dir, "", &CancellationToken::new(), |_| {})
            .await
            .unwrap_err();
        assert!(error.to_string().contains("checksum"));
        assert!(!dir.join("model.bin").exists());
        assert!(!dir.join("model.bin.part").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn intact_files_are_kept_and_damaged_ones_refetched() {
        let good = b"good file".to_vec();
        let fresh = b"fresh copy".to_vec();
        // Only the damaged file is served: fetching the intact one would 404.
        let base = serve(vec![("/files/b.bin", fresh.clone(), false)]);
        let dir = std::env::temp_dir().join(format!("kuralstudio-repair-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.bin"), &good).unwrap();
        std::fs::write(dir.join("b.bin"), b"broken bit").unwrap(); // same length, wrong bytes
        let files = vec![
            file_at(&base, "a.bin", &good, Some(hex::encode(Sha256::digest(&good)))),
            file_at(&base, "b.bin", &fresh, Some(hex::encode(Sha256::digest(&fresh)))),
        ];
        download_files(&http_client().unwrap(), &files, &dir, "", &CancellationToken::new(), |_| {})
            .await
            .unwrap();
        assert_eq!(std::fs::read(dir.join("b.bin")).unwrap(), fresh);
        assert_eq!(inspect_directory(&dir).0, ModelStatusState::Ready);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn git_blob_sha1_matches_git() {
        let dir = std::env::temp_dir().join(format!("kuralstudio-sha1-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hello.txt");
        std::fs::write(&path, b"hello\n").unwrap();
        // `printf 'hello\n' | git hash-object --stdin`
        let (_, _, sha1) = hash_file(&path, true).unwrap();
        assert_eq!(sha1.unwrap(), "ce013625030ba8dba906f756967f9e9ca394464a");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn masked_lfs_oids_are_ignored() {
        assert!(is_hex(&"a".repeat(64), 64));
        assert!(!is_hex(&"*".repeat(64), 64));
    }

    #[tokio::test]
    async fn nested_directories_keep_repo_root_paths() {
        let source = b"py".to_vec();
        let base = serve(vec![
            (
                "/tree",
                serde_json::json!([{"type":"directory","path":"pkg"}]).to_string().into_bytes(),
                false,
            ),
            (
                "/tree/pkg",
                serde_json::json!([{"type":"directory","path":"pkg/inner"}]).to_string().into_bytes(),
                false,
            ),
            (
                "/tree/pkg/inner",
                serde_json::json!([{"type":"file","path":"pkg/inner/model.py","size": source.len()}])
                    .to_string()
                    .into_bytes(),
                false,
            ),
            ("/files/pkg/inner/model.py", source.clone(), false),
        ]);
        let client = http_client().unwrap();
        let files = collect_files(&client, &format!("{base}/tree"), &format!("{base}/files"), "")
            .await
            .unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].relative_path, "pkg/inner/model.py");
        assert!(files[0].url.ends_with("/files/pkg/inner/model.py"));
    }

    #[test]
    fn normalize_hf_repo_accepts_urls_and_ids() {
        assert_eq!(
            normalize_hf_repo("ai4bharat/IndicF5").unwrap(),
            "ai4bharat/IndicF5"
        );
        assert_eq!(
            normalize_hf_repo("https://huggingface.co/ai4bharat/IndicF5").unwrap(),
            "ai4bharat/IndicF5"
        );
        assert!(normalize_hf_repo("not-a-repo").is_err());
    }
}
