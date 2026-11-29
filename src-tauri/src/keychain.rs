use crate::error::AppError;

const SERVICE: &str = "com.kuralstudio.app";
const HF_USER: &str = "hf_token";
pub const OPENAI_USER: &str = "openai_api_key";
pub const GEMINI_USER: &str = "gemini_api_key";

fn normalize(token: &str) -> String {
    token.chars().filter(|ch| !ch.is_whitespace()).collect()
}

pub fn save_hf_token(token: &str) -> Result<(), AppError> {
    save_secret(HF_USER, token, "Hugging Face Read token")
}

pub fn clear_hf_token() -> Result<(), AppError> {
    clear_secret(HF_USER, "Hugging Face token")
}

pub fn get_hf_token() -> Result<Option<String>, AppError> {
    get_secret(HF_USER, "Hugging Face token")
}

pub fn has_hf_token() -> Result<bool, AppError> {
    Ok(get_hf_token()?.is_some())
}

pub fn save_openai_key(token: &str) -> Result<(), AppError> {
    save_secret(OPENAI_USER, token, "OpenAI API key")
}

pub fn clear_openai_key() -> Result<(), AppError> {
    clear_secret(OPENAI_USER, "OpenAI API key")
}

pub fn get_openai_key() -> Result<Option<String>, AppError> {
    get_secret(OPENAI_USER, "OpenAI API key")
}

pub fn save_gemini_key(token: &str) -> Result<(), AppError> {
    save_secret(GEMINI_USER, token, "Gemini API key")
}

pub fn clear_gemini_key() -> Result<(), AppError> {
    clear_secret(GEMINI_USER, "Gemini API key")
}

pub fn get_gemini_key() -> Result<Option<String>, AppError> {
    get_secret(GEMINI_USER, "Gemini API key")
}

fn save_secret(account: &str, token: &str, label: &str) -> Result<(), AppError> {
    let token = normalize(token);
    if token.is_empty() {
        return Err(AppError::io(format!("Enter a {label} before saving.")));
    }
    store(account, &token, label)
}

fn clear_secret(account: &str, label: &str) -> Result<(), AppError> {
    remove(account, label)
}

fn get_secret(account: &str, label: &str) -> Result<Option<String>, AppError> {
    read(account, label)
}

#[cfg(target_os = "macos")]
fn store(account: &str, token: &str, label: &str) -> Result<(), AppError> {
    let output = std::process::Command::new("security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            SERVICE,
            "-a",
            account,
            "-w",
            token,
        ])
        .output()
        .map_err(|_| AppError::io(format!("Could not open the system keychain for the {label}.")))?;
    if output.status.success() {
        return Ok(());
    }
    Err(AppError::io(keychain_failure(
        &format!("Could not save the {label} in the system keychain."),
        &output.stderr,
        token,
    )))
}

#[cfg(target_os = "macos")]
fn read(account: &str, label: &str) -> Result<Option<String>, AppError> {
    let output = std::process::Command::new("security")
        .args(["find-generic-password", "-s", SERVICE, "-a", account, "-w"])
        .output()
        .map_err(|_| AppError::io(format!("Could not read the {label} from the system keychain.")))?;
    if output.status.success() {
        let token = normalize(&String::from_utf8_lossy(&output.stdout));
        return Ok((!token.is_empty()).then_some(token));
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    if detail.contains("could not be found") || output.status.code() == Some(44) {
        return Ok(None);
    }
    Err(AppError::io(format!(
        "Could not read the {label} from the system keychain."
    )))
}

#[cfg(target_os = "macos")]
fn remove(account: &str, label: &str) -> Result<(), AppError> {
    let output = std::process::Command::new("security")
        .args(["delete-generic-password", "-s", SERVICE, "-a", account])
        .output()
        .map_err(|_| {
            AppError::io(format!(
                "Could not remove the {label} from the system keychain."
            ))
        })?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    if detail.contains("could not be found") || output.status.code() == Some(44) {
        return Ok(());
    }
    Err(AppError::io(format!(
        "Could not remove the {label} from the system keychain."
    )))
}

#[cfg(not(target_os = "macos"))]
fn entry(account: &str, label: &str) -> Result<keyring::Entry, AppError> {
    keyring::Entry::new(SERVICE, account)
        .map_err(|_| AppError::io(format!("Could not open the system keychain for the {label}.")))
}

#[cfg(not(target_os = "macos"))]
fn store(account: &str, token: &str, label: &str) -> Result<(), AppError> {
    entry(account, label)?
        .set_password(token)
        .map_err(|_| AppError::io(format!("Could not save the {label} in the system keychain.")))
}

#[cfg(not(target_os = "macos"))]
fn read(account: &str, label: &str) -> Result<Option<String>, AppError> {
    match entry(account, label)?.get_password() {
        Ok(token) => {
            let token = normalize(&token);
            Ok((!token.is_empty()).then_some(token))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(AppError::io(format!(
            "Could not read the {label} from the system keychain."
        ))),
    }
}

#[cfg(not(target_os = "macos"))]
fn remove(account: &str, label: &str) -> Result<(), AppError> {
    match entry(account, label)?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(AppError::io(format!(
            "Could not remove the {label} from the system keychain."
        ))),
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
