use crate::error::AppError;

const SERVICE: &str = "com.kuralstudio.app";
const USER: &str = "hf_token";

fn normalize(token: &str) -> String {
    token.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// Stores a Hugging Face Read token. The token is never written to logs.
pub fn save_hf_token(token: &str) -> Result<(), AppError> {
    let token = normalize(token);
    if token.is_empty() {
        return Err(AppError::io(
            "Enter a Hugging Face Read token before saving.",
        ));
    }
    store(&token)
}

pub fn clear_hf_token() -> Result<(), AppError> {
    remove()
}

pub fn get_hf_token() -> Result<Option<String>, AppError> {
    read()
}

pub fn has_hf_token() -> Result<bool, AppError> {
    Ok(get_hf_token()?.is_some())
}

#[cfg(target_os = "macos")]
fn store(token: &str) -> Result<(), AppError> {
    let output = std::process::Command::new("security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            SERVICE,
            "-a",
            USER,
            "-w",
            token,
        ])
        .output()
        .map_err(|_| AppError::io("Could not open the system keychain for the Hugging Face token."))?;
    if output.status.success() {
        return Ok(());
    }
    Err(AppError::io(keychain_failure(
        "Could not save the Hugging Face token in the system keychain.",
        &output.stderr,
        token,
    )))
}

#[cfg(target_os = "macos")]
fn read() -> Result<Option<String>, AppError> {
    let output = std::process::Command::new("security")
        .args(["find-generic-password", "-s", SERVICE, "-a", USER, "-w"])
        .output()
        .map_err(|_| AppError::io("Could not read the Hugging Face token from the system keychain."))?;
    if output.status.success() {
        let token = normalize(&String::from_utf8_lossy(&output.stdout));
        return Ok((!token.is_empty()).then_some(token));
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    if detail.contains("could not be found") || output.status.code() == Some(44) {
        return Ok(None);
    }
    Err(AppError::io(
        "Could not read the Hugging Face token from the system keychain.",
    ))
}

#[cfg(target_os = "macos")]
fn remove() -> Result<(), AppError> {
    let output = std::process::Command::new("security")
        .args(["delete-generic-password", "-s", SERVICE, "-a", USER])
        .output()
        .map_err(|_| {
            AppError::io("Could not remove the Hugging Face token from the system keychain.")
        })?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    if detail.contains("could not be found") || output.status.code() == Some(44) {
        return Ok(());
    }
    Err(AppError::io(
        "Could not remove the Hugging Face token from the system keychain.",
    ))
}

#[cfg(not(target_os = "macos"))]
fn entry() -> Result<keyring::Entry, AppError> {
    keyring::Entry::new(SERVICE, USER)
        .map_err(|_| AppError::io("Could not open the system keychain for the Hugging Face token."))
}

#[cfg(not(target_os = "macos"))]
fn store(token: &str) -> Result<(), AppError> {
    entry()?
        .set_password(token)
        .map_err(|_| AppError::io("Could not save the Hugging Face token in the system keychain."))
}

#[cfg(not(target_os = "macos"))]
fn read() -> Result<Option<String>, AppError> {
    match entry()?.get_password() {
        Ok(token) => {
            let token = normalize(&token);
            Ok((!token.is_empty()).then_some(token))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(AppError::io(
            "Could not read the Hugging Face token from the system keychain.",
        )),
    }
}

#[cfg(not(target_os = "macos"))]
fn remove() -> Result<(), AppError> {
    match entry()?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(AppError::io(
            "Could not remove the Hugging Face token from the system keychain.",
        )),
    }
}

#[cfg(target_os = "macos")]
fn keychain_failure(prefix: &str, stderr: &[u8], token: &str) -> String {
    let detail = String::from_utf8_lossy(stderr)
        .replace(token, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if detail.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix} {detail}")
    }
}
