//! Check a Hugging Face token against the gated IndicF5 repo *before* a 1.4 GB
//! download starts, and say exactly what to fix when it cannot be used.
//! Nothing from the account is stored: only the user name is shown back.

use serde::{Deserialize, Serialize};

use crate::downloader::{http_client, INDICF5_REPO, INDICF5_REVISION};
use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HfAccessStatus {
    /// Token works and the model can be downloaded.
    Ok,
    NoToken,
    /// Does not look like a Hugging Face token at all.
    BadFormat,
    /// Hugging Face does not recognise the token (typo, expired, revoked).
    Invalid,
    /// Token is fine but the account has not accepted the model's terms.
    NeedsTerms,
    /// Fine-grained token without "read access to public gated repos".
    NeedsGatedScope,
    /// Account email not confirmed, which gated repos require.
    EmailUnverified,
    /// Could not reach huggingface.co.
    Offline,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HfAccess {
    pub status: HfAccessStatus,
    pub user_name: Option<String>,
    pub message: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WhoAmI {
    name: Option<String>,
    email_verified: Option<bool>,
    auth: Option<WhoAmIAuth>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WhoAmIAuth {
    access_token: Option<AccessToken>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccessToken {
    role: Option<String>,
}

pub async fn check(token: &str) -> HfAccess {
    check_at("https://huggingface.co", token).await
}

pub fn into_error(access: &HfAccess) -> Option<AppError> {
    match access.status {
        HfAccessStatus::Ok => None,
        HfAccessStatus::Offline => Some(AppError::DownloadFailed(access.message.clone())),
        _ => Some(AppError::HfAuthFailed(access.message.clone())),
    }
}

async fn check_at(base: &str, token: &str) -> HfAccess {
    let token = token.trim();
    if token.is_empty() {
        return result(
            HfAccessStatus::NoToken,
            None,
            "Paste a Hugging Face Read token to download the voice model.",
        );
    }
    if !token.starts_with("hf_") || token.len() < 20 || token.chars().any(char::is_whitespace) {
        return result(
            HfAccessStatus::BadFormat,
            None,
            "That does not look like a Hugging Face token. Tokens start with hf_ — copy it again from huggingface.co/settings/tokens.",
        );
    }
    let Ok(client) = http_client() else {
        return offline();
    };
    let Ok(response) = client
        .get(format!("{base}/api/whoami-v2"))
        .bearer_auth(token)
        .send()
        .await
    else {
        return offline();
    };
    if response.status().as_u16() == 401 {
        return result(
            HfAccessStatus::Invalid,
            None,
            "Hugging Face did not accept this token. It may have a typo or have been deleted — create a new Read token at huggingface.co/settings/tokens.",
        );
    }
    if !response.status().is_success() {
        return offline();
    }
    let who: WhoAmI = response.json().await.unwrap_or_default();
    let name = who.name.clone();
    let fine_grained = who
        .auth
        .and_then(|auth| auth.access_token)
        .and_then(|token| token.role)
        .is_some_and(|role| role.eq_ignore_ascii_case("fineGrained"));

    // Ask for one small file at the exact version we download.
    let probe = format!("{base}/{INDICF5_REPO}/resolve/{INDICF5_REVISION}/config.json");
    let Ok(response) = client.get(probe).bearer_auth(token).send().await else {
        return offline();
    };
    match response.status().as_u16() {
        200..=299 => result(
            HfAccessStatus::Ok,
            name.clone(),
            &match &name {
                Some(name) => format!("Signed in as {name}. IndicF5 is ready to download."),
                None => "Token works. IndicF5 is ready to download.".into(),
            },
        ),
        401 => result(
            HfAccessStatus::Invalid,
            name,
            "Hugging Face did not accept this token for IndicF5. Create a new Read token at huggingface.co/settings/tokens.",
        ),
        403 if who.email_verified == Some(false) => result(
            HfAccessStatus::EmailUnverified,
            name,
            "Confirm your email address on Hugging Face (check your inbox), then accept the IndicF5 terms. Gated models need a confirmed email.",
        ),
        403 if fine_grained => result(
            HfAccessStatus::NeedsGatedScope,
            name,
            "This fine-grained token cannot read gated models. Edit it on huggingface.co/settings/tokens and tick \"Read access to contents of all public gated repos you can access\", or create a classic Read token.",
        ),
        403 => result(
            HfAccessStatus::NeedsTerms,
            name,
            "Your token works, but this account has not accepted the IndicF5 terms yet. Open huggingface.co/ai4bharat/IndicF5, sign in, click \"Agree and access repository\", then check again.",
        ),
        _ => offline(),
    }
}

fn offline() -> HfAccess {
    result(
        HfAccessStatus::Offline,
        None,
        "Could not reach huggingface.co. Check your internet connection (or VPN / firewall) and try again.",
    )
}

fn result(status: HfAccessStatus, user_name: Option<String>, message: &str) -> HfAccess {
    HfAccess {
        status,
        user_name,
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Answers whoami and the probe with fixed statuses.
    fn serve(whoami: (u16, &'static str), probe: u16) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut buffer = [0u8; 2048];
                let _ = stream.read(&mut buffer);
                let request = String::from_utf8_lossy(&buffer);
                let (status, body) = if request.contains("/api/whoami-v2") {
                    whoami
                } else {
                    (probe, "{}")
                };
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    const TOKEN: &str = "hf_abcdefghijklmnopqrstuvwxyz";
    const CLASSIC: &str = r#"{"name":"asha","emailVerified":true,"auth":{"accessToken":{"role":"read"}}}"#;

    #[tokio::test]
    async fn format_is_checked_before_any_request() {
        assert_eq!(check_at("http://127.0.0.1:9", "").await.status, HfAccessStatus::NoToken);
        assert_eq!(check_at("http://127.0.0.1:9", "abc").await.status, HfAccessStatus::BadFormat);
    }

    #[tokio::test]
    async fn statuses_are_told_apart() {
        let ok = check_at(&serve((200, CLASSIC), 200), TOKEN).await;
        assert_eq!(ok.status, HfAccessStatus::Ok);
        assert_eq!(ok.user_name.as_deref(), Some("asha"));

        let bad = check_at(&serve((401, "{}"), 200), TOKEN).await;
        assert_eq!(bad.status, HfAccessStatus::Invalid);

        let terms = check_at(&serve((200, CLASSIC), 403), TOKEN).await;
        assert_eq!(terms.status, HfAccessStatus::NeedsTerms);

        let fine = r#"{"name":"asha","emailVerified":true,"auth":{"accessToken":{"role":"fineGrained"}}}"#;
        let scope = check_at(&serve((200, fine), 403), TOKEN).await;
        assert_eq!(scope.status, HfAccessStatus::NeedsGatedScope);

        let unverified = r#"{"name":"asha","emailVerified":false,"auth":{"accessToken":{"role":"read"}}}"#;
        let email = check_at(&serve((200, unverified), 403), TOKEN).await;
        assert_eq!(email.status, HfAccessStatus::EmailUnverified);
    }

    #[tokio::test]
    async fn unreachable_server_reads_as_offline() {
        let access = check_at("http://127.0.0.1:9", TOKEN).await;
        assert_eq!(access.status, HfAccessStatus::Offline);
    }
}
