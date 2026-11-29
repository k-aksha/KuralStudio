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
}

#[derive(Debug, Deserialize)]
struct TreeEntry {
    #[serde(rename = "type")]
    kind: String,
    path: String,
    size: Option<u64>,
    lfs: Option<LfsInfo>,
}

#[derive(Debug, Deserialize)]
struct LfsInfo {
    size: Option<u64>,
}

pub fn http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .user_agent("kuralstudio/0.1")
        .build()
        .map_err(|_| AppError::io("Could not start the download."))
}

pub fn vocos_files() -> Vec<RemoteFile> {
    ["config.yaml", "pytorch_model.bin"]
        .into_iter()
        .map(|name| RemoteFile {
            relative_path: name.to_string(),
            size: 0,
            url: format!("https://huggingface.co/{VOCOS_REPO}/resolve/main/{name}"),
        })
        .collect()
}

#[allow(dead_code)]
pub async fn indicf5_files(token: &str) -> Result<Vec<RemoteFile>, AppError> {
    hf_repo_files(INDICF5_REPO, token).await
}

pub async fn hf_repo_files(repo: &str, token: &str) -> Result<Vec<RemoteFile>, AppError> {
    let repo = normalize_hf_repo(repo)?;
    let tree_url = format!("https://huggingface.co/api/models/{repo}/tree/main");
    let resolve_base = format!("https://huggingface.co/{repo}/resolve/main");
    let client = http_client()?;
    collect_files(&client, &tree_url, &resolve_base, token).await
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
        if !should_download(&entry.path) {
            continue;
        }
        let size = entry
            .lfs
            .as_ref()
            .and_then(|lfs| lfs.size)
            .or(entry.size)
            .unwrap_or(0);
        let url = format!("{resolve_base}/{}", encode_path(&entry.path));
        files.push(RemoteFile {
            relative_path: entry.path,
            size,
            url,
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
    let mut verified = Vec::new();
    let mut completed_bytes = 0u64;
    let mut partials = Vec::new();

    for (index, file) in files.iter().enumerate() {
        if cancel.is_cancelled() {
            cleanup_partials(&partials).await;
            return Err(AppError::DownloadCancelled);
        }
        let dest = dest_dir.join(&file.relative_path);
        let part = part_path(&dest);
        partials.push(part.clone());
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|_| AppError::io("Could not create the model folder."))?;
        }
        let digest = match download_one(
            client,
            file,
            &part,
            token,
            cancel,
            index as u32 + 1,
            files.len() as u32,
            completed_bytes,
            total_bytes,
            &mut on_progress,
        )
        .await
        {
            Ok(digest) => digest,
            Err(error) => {
                cleanup_partials(&partials).await;
                return Err(error);
            }
        };
        tokio::fs::rename(&part, &dest).await.map_err(|_| {
            AppError::DownloadFailed(format!("Could not save {}.", file.relative_path))
        })?;
        let _ = partials.pop();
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
        file_index: files.len() as u32,
        total_files: files.len() as u32,
        downloaded_bytes: total_bytes,
        total_bytes,
        overall_percent: 100.0,
        speed_bytes_per_sec: 0.0,
    });
    Ok(())
}

async fn download_one(
    client: &reqwest::Client,
    file: &RemoteFile,
    part: &Path,
    token: &str,
    cancel: &CancellationToken,
    file_index: u32,
    total_files: u32,
    completed_bytes: u64,
    total_bytes: u64,
    on_progress: &mut impl FnMut(DownloadProgressEvent),
) -> Result<String, AppError> {
    let mut request = client.get(&file.url);
    if !token.trim().is_empty() {
        request = request.header("Authorization", format!("Bearer {}", token.trim()));
    }
    let response = request.send().await.map_err(|_| {
        AppError::DownloadFailed(format!("Could not download {}.", file.relative_path))
    })?;
    match response.status().as_u16() {
        401 | 403 => return Err(AppError::hf_auth_failed()),
        status if !response.status().is_success() => {
            return Err(AppError::DownloadFailed(format!(
                "Could not download {} (status {status}).",
                file.relative_path
            )));
        }
        _ => {}
    }
    let expected = file
        .size
        .max(response.content_length().unwrap_or(0));
    let mut stream = response.bytes_stream();
    let mut writer = tokio::fs::File::create(part).await.map_err(|_| {
        AppError::DownloadFailed(format!("Could not write {}.", file.relative_path))
    })?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut window_start = Instant::now();
    let mut window_bytes = 0u64;

    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                drop(writer);
                let _ = tokio::fs::remove_file(part).await;
                return Err(AppError::DownloadCancelled);
            }
            chunk = stream.next() => {
                match chunk {
                    Some(Ok(bytes)) => {
                        hasher.update(&bytes);
                        writer.write_all(&bytes).await.map_err(|_| {
                            AppError::DownloadFailed(format!("Could not write {}.", file.relative_path))
                        })?;
                        downloaded += bytes.len() as u64;
                        window_bytes += bytes.len() as u64;
                        if last_emit.elapsed() >= Duration::from_millis(100) {
                            let elapsed = window_start.elapsed().as_secs_f64().max(0.001);
                            let speed = window_bytes as f64 / elapsed;
                            let seen = completed_bytes + downloaded;
                            on_progress(DownloadProgressEvent {
                                file_name: file.relative_path.clone(),
                                file_index,
                                total_files,
                                downloaded_bytes: seen,
                                total_bytes,
                                overall_percent: (seen as f64 / total_bytes as f64) * 100.0,
                                speed_bytes_per_sec: speed,
                            });
                            last_emit = Instant::now();
                            window_start = Instant::now();
                            window_bytes = 0;
                        }
                    }
                    Some(Err(_)) => {
                        return Err(AppError::DownloadFailed(format!(
                            "The download of {} was interrupted.",
                            file.relative_path
                        )));
                    }
                    None => break,
                }
            }
        }
    }
    writer
        .flush()
        .await
        .map_err(|_| AppError::DownloadFailed(format!("Could not write {}.", file.relative_path)))?;
    drop(writer);
    if expected > 0 && downloaded != expected {
        let _ = tokio::fs::remove_file(part).await;
        return Err(AppError::DownloadFailed(format!(
            "{} was incomplete.",
            file.relative_path
        )));
    }
    Ok(hex::encode(hasher.finalize()))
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

fn should_download(path: &str) -> bool {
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

async fn cleanup_partials(paths: &[PathBuf]) {
    for path in paths {
        let _ = tokio::fs::remove_file(path).await;
    }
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
            for _ in 0..8 {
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
                if let Some(index) = found {
                    let (_, bytes, drip) = bodies[index].clone();
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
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
    async fn cancel_removes_partial_files() {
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
            tokio::time::sleep(Duration::from_millis(120)).await;
            cancel_task.cancel();
        });
        let error = download_files(&client, &files, &dir, "", &cancel, |_| {})
            .await
            .unwrap_err();
        assert_eq!(error.code(), "DOWNLOAD_CANCELLED");
        assert!(!dir.join("model.bin.part").exists());
        assert!(!dir.join("model.bin").exists());
        let _ = std::fs::remove_dir_all(dir);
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
