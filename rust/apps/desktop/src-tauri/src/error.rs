//! The one error type every command returns. It serializes as
//! `{ "kind": "...", "message": "..." }` so the window can branch on `kind`.

use autoessay_pipeline::PipelineError;
use serde::Serialize;

/// What went wrong, in a shape the window can act on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppError {
    /// No OpenRouter key in Credential Manager, the environment or `.env`.
    #[error("{message}")]
    MissingKey { message: String },
    /// OpenRouter answered 401 or 403.
    #[error("{message}")]
    KeyRejected { message: String },
    /// OpenRouter answered 429 after its own retries.
    #[error("{message}")]
    RateLimited { message: String },
    /// The provider kept failing with 5xx.
    #[error("{message}")]
    ProviderUnavailable { message: String },
    /// Offline, DNS or connection failure.
    #[error("{message}")]
    Network { message: String },
    /// Bad input from the window. `field` names the form field when known.
    #[error("{message}")]
    InvalidInput {
        message: String,
        field: Option<String>,
    },
    /// The style profile does not exist.
    #[error("{message}")]
    ProfileNotFound { message: String },
    /// A file could not be read or written.
    #[error("{message}")]
    Io {
        path: Option<String>,
        message: String,
    },
    /// Another run or section job is already going.
    #[error("{message}")]
    Busy { message: String },
    /// The user pressed Cancel. Files written so far are kept.
    #[error("cancelled")]
    Cancelled,
    /// Anything else.
    #[error("{message}")]
    Internal { message: String },
}

impl AppError {
    pub fn invalid(message: impl Into<String>, field: Option<&str>) -> Self {
        AppError::InvalidInput {
            message: message.into(),
            field: field.map(str::to_string),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        AppError::Internal {
            message: message.into(),
        }
    }

    pub fn io(path: Option<&std::path::Path>, error: impl std::fmt::Display) -> Self {
        AppError::Io {
            path: path.map(|p| p.display().to_string()),
            message: error.to_string(),
        }
    }
}

/// Sort a provider error message into the kinds the window shows differently.
pub fn classify_llm_message(message: &str) -> AppError {
    let message = message.to_string();
    let lower = message.to_lowercase();
    if lower.contains("http 401") || lower.contains("http 403") {
        AppError::KeyRejected {
            message: "OpenRouter rejected the API key. Check it in Settings.".into(),
        }
    } else if lower.contains("http 429") {
        AppError::RateLimited { message }
    } else if lower.contains("http 5") {
        AppError::ProviderUnavailable { message }
    } else if lower.contains("transport")
        || lower.contains("dns")
        || lower.contains("connect")
        || lower.contains("timed out")
    {
        AppError::Network { message }
    } else if lower.contains("requires") && lower.contains("in environment") {
        AppError::MissingKey { message }
    } else {
        AppError::Internal { message }
    }
}

impl From<PipelineError> for AppError {
    fn from(error: PipelineError) -> Self {
        match error {
            PipelineError::MissingKey(message) => AppError::MissingKey { message },
            PipelineError::Cancelled => AppError::Cancelled,
            PipelineError::ProfileNotFound(name) => AppError::ProfileNotFound {
                message: format!("style profile not found: {name}"),
            },
            PipelineError::InvalidInput(message) => AppError::InvalidInput {
                message,
                field: None,
            },
            PipelineError::Io(error) => AppError::io(None, error),
            PipelineError::Llm(message) => classify_llm_message(&message),
            other => AppError::internal(other.to_string()),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        AppError::io(None, error)
    }
}

/// Result alias for commands.
pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn errors_serialize_with_a_kind_tag() {
        let json = serde_json::to_value(AppError::Cancelled).unwrap_or_default();
        assert_eq!(json["kind"], "cancelled");
        let json =
            serde_json::to_value(AppError::invalid("too short", Some("seed"))).unwrap_or_default();
        assert_eq!(json["kind"], "invalid_input");
        assert_eq!(json["field"], "seed");
    }

    #[test]
    fn provider_errors_are_sorted_by_kind() {
        let kind = |m: &str| match AppError::from(PipelineError::Llm(m.into())) {
            AppError::KeyRejected { .. } => "rejected",
            AppError::RateLimited { .. } => "rate",
            AppError::ProviderUnavailable { .. } => "down",
            AppError::Network { .. } => "network",
            _ => "other",
        };
        assert_eq!(kind("HTTP 401: bad key"), "rejected");
        assert_eq!(kind("HTTP 429: slow down"), "rate");
        assert_eq!(kind("HTTP 503: busy"), "down");
        assert_eq!(kind("http transport error: dns failure"), "network");
        assert_eq!(kind("something odd"), "other");
        assert_eq!(
            AppError::from(PipelineError::Cancelled),
            AppError::Cancelled
        );
    }
}
