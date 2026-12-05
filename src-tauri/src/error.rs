use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use thiserror::Error;

/// Structured error returned across IPC. The UI only ever sees `code` and `message`.
#[derive(Debug, Error)]
#[allow(dead_code)]
pub enum AppError {
    #[error("Accept the consent notice before using KuralStudio.")]
    ConsentRequired,
    #[error("The Tamil voice model is not installed yet.")]
    ModelNotInstalled,
    #[error("{0}")]
    HfAuthFailed(String),
    #[error("{0}")]
    DownloadFailed(String),
    #[error("The model download was cancelled.")]
    DownloadCancelled,
    #[error("{0}")]
    InvalidAudio(String),
    #[error("A voice generation is already running. Wait for it to finish or cancel it.")]
    EngineBusy,
    #[error("{0}")]
    EngineCrashed(String),
    #[error("Speech generation was cancelled.")]
    GenerationCancelled,
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Db(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ConsentRequired => "CONSENT_REQUIRED",
            Self::ModelNotInstalled => "MODEL_NOT_INSTALLED",
            Self::HfAuthFailed(_) => "HF_AUTH_FAILED",
            Self::DownloadFailed(_) => "DOWNLOAD_FAILED",
            Self::DownloadCancelled => "DOWNLOAD_CANCELLED",
            Self::InvalidAudio(_) => "INVALID_AUDIO",
            Self::EngineBusy => "ENGINE_BUSY",
            Self::EngineCrashed(_) => "ENGINE_CRASHED",
            Self::GenerationCancelled => "GENERATION_CANCELLED",
            Self::Io(_) => "IO_ERROR",
            Self::Db(_) => "DB_ERROR",
        }
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::Io(message.into())
    }

    pub fn db(message: impl Into<String>) -> Self {
        Self::Db(message.into())
    }

    /// 401: the token itself is wrong, expired or revoked.
    pub fn hf_token_invalid() -> Self {
        Self::HfAuthFailed(
            "Hugging Face did not accept this token. Create a new Read token at huggingface.co/settings/tokens and paste it again.".into(),
        )
    }

    /// 403: the token is fine but has no access to the gated model yet.
    pub fn hf_auth_failed() -> Self {
        Self::HfAuthFailed(
            "Hugging Face refused this token. Accept the terms on huggingface.co/ai4bharat/IndicF5, then save a valid Read token.".into(),
        )
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry("code", self.code())?;
        map.serialize_entry("message", &self.to_string())?;
        map.end()
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(_: rusqlite::Error) -> Self {
        Self::db("Could not read or write the local database.")
    }
}

impl From<std::io::Error> for AppError {
    fn from(_: std::io::Error) -> Self {
        Self::io("Could not access a local file.")
    }
}

#[cfg(test)]
mod tests {
    use super::AppError;

    #[test]
    fn errors_serialize_as_code_and_message() {
        let samples = [
            AppError::ConsentRequired,
            AppError::ModelNotInstalled,
            AppError::hf_auth_failed(),
            AppError::DownloadFailed("The download stopped before the file finished.".into()),
            AppError::DownloadCancelled,
            AppError::InvalidAudio("This clip is shorter than 1.5 seconds.".into()),
            AppError::EngineBusy,
            AppError::EngineCrashed("The voice engine stopped unexpectedly.".into()),
            AppError::GenerationCancelled,
            AppError::io("Could not save the Hugging Face token in the system keychain."),
            AppError::db("Could not read or write the local database."),
        ];

        for error in samples {
            let value = serde_json::to_value(&error).unwrap();
            assert!(value.get("code").is_some());
            assert_eq!(value["code"], error.code());
            assert_eq!(value["message"], error.to_string());
            assert!(!value["message"].as_str().unwrap().contains("traceback"));
        }

        let auth = serde_json::to_value(AppError::hf_auth_failed()).unwrap();
        assert_eq!(auth["code"], "HF_AUTH_FAILED");
        assert!(auth["message"].as_str().unwrap().contains("IndicF5"));
    }
}
